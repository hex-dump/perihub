<script lang="ts">
  // A Logitech device behind a receiver that PeriHub knows by the features it reports: what it is and
  // what it can do, its battery and DPI as they are now, and the DPI as an experimental change (in the
  // device's RAM, set again every time it connects). Everything else is only read.
  import { onDestroy } from "svelte";
  import { api, errorText, type LogitechLive, type ReceiverReport, type UnsupportedReceiverDevice } from "../lib/api";
  import { reportRateLabel } from "../lib/keys";
  import { EFFECT, capabilities, effectName, gkeysUsable, kindName, layoutName, lightsDrivable, logitechName, zoneName } from "../lib/logitechFeatures";
  import DeviceHead from "../components/DeviceHead.svelte";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import Section from "../components/Section.svelte";
  import DeviceStage from "../components/DeviceStage.svelte";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { receiverTest } from "../lib/testReport";
  import DeviceTestReport from "../components/DeviceTestReport.svelte";
  import LogitechControls from "../components/LogitechControls.svelte";
  import LogitechGKeys from "../components/LogitechGKeys.svelte";
  import LogitechLights from "../components/LogitechLights.svelte";
  import NoWarranty from "../components/NoWarranty.svelte";
  import UnifyingPermission from "../components/UnifyingPermission.svelte";
  import KeyboardDeck from "../components/KeyboardDeck.svelte";
  import { logitechKeyUsage, logitechLayoutKey, logitechSize } from "../lib/keyboardColors";
  import type { KeyCap } from "../lib/keys";
  import { readOnly } from "../lib/readOnly.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import type { MessageKey } from "../lib/i18n/index.svelte";

  interface Props {
    receiver: ReceiverReport | null;
    device: UnsupportedReceiverDevice | null;
    /** Running programs that set Logitech devices' settings themselves, such as "Solaar". */
    programs?: string[];
    /** PeriHub runs as a Flatpak and cannot see whether such a program runs. */
    sandboxed?: boolean;
  }

  let { receiver, device, programs = [], sandboxed = false }: Props = $props();

  const LIVE_MS = 2000;

  const found = $derived(device ? capabilities(device) : null);
  const name = $derived(device?.name ?? t("devices.logitech.deviceLower"));
  const kind = $derived(kindName(device?.kind ?? null).toLowerCase());
  /** PeriHub has the device open: it answers, and its DPI can be read and changed. */
  const open = $derived(!!device && !!receiver && receiver.open_slots.includes(device.slot));
  /** A device on its own connection that PeriHub did not open, on purpose (its node carries typing): not a fault. */
  const closed = $derived(!!receiver && receiver.direct && !receiver.reachable && !open);
  /** Closed because its HID++ shares a node with the typing: said as "Not opened (typing)", as in the list of devices. */
  const sharedTyping = $derived(closed && !!device?.read_errors.some((error) => error.includes("shares a device node with the keyboard's typing")));
  /** The DPI can be changed: adjustable DPI and no onboard profiles, whose active profile sets the DPI
   * (as in the core's `dpi_changeable`). */
  const changeable = $derived(!!device?.dpi && !device.onboard && !device.read_only);
  /** PeriHub can drive the keyboard's lights in host mode (experimental). */
  const drivable = $derived(!!device && lightsDrivable(device));
  /** PeriHub can get the keyboard's G keys and run software macros with them (experimental). */
  const hasGkeys = $derived(!!device && gkeysUsable(device));
  let live = $state<LogitechLive | null>(null);
  /** Any experimental control is offered on this device. */
  const experimental = $derived(changeable || drivable || hasGkeys || !!live?.controls_changeable);
  /** The "No warranty" box is asked once per model. */
  const warrantyKey = $derived(`dpi:${name}`);

  let dpi = $state<number | null>(null);
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  /** Waiting for the "No warranty" box before the first change. */
  let asking = $state(false);
  let understood = $state(false);

  async function refresh() {
    if (!device || !receiver || !open || busy || document.hidden) return;
    try {
      live = await api.logitechLive(receiver.product_id, device.slot);
      if (dpi === null && live.dpi !== null) dpi = live.dpi;
    } catch {
      /* asleep or busy: tried again later */
    }
  }

  $effect(() => {
    if (open) refresh();
    else live = null;
  });
  const poll = setInterval(refresh, LIVE_MS);
  onDestroy(() => clearInterval(poll));

  async function run(label: string, task: () => Promise<void>, done: string) {
    busy = label;
    error = message = null;
    try {
      await task();
      message = done;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
    await refresh();
  }

  function apply() {
    if (dpi === null) return;
    if (!noWarrantyAccepted(warrantyKey)) {
      asking = true;
      return;
    }
    const value = dpi;
    run(t("devices.logitech.settingDpi"), () => api.logitechSetDpi(receiver!.product_id, device!.slot, value), t("devices.logitech.dpiSet", { value }));
  }

  function confirm() {
    asking = false;
    understood = false;
    acceptNoWarranty(warrantyKey);
    apply();
  }

  function reset() {
    dpi = null;
    run(
      t("devices.logitech.puttingDpiBack"),
      () => api.logitechResetDpi(receiver!.product_id, device!.slot),
      t("devices.logitech.dpiBack"),
    );
  }

  function dpiText(caps: NonNullable<UnsupportedReceiverDevice["dpi"]>): string {
    if (caps.list.length) return caps.list.join(", ");
    return caps.step ? t("devices.logitech.rangeStep", { min: caps.min, max: caps.max, step: caps.step }) : t("devices.logitech.range", { min: caps.min, max: caps.max });
  }

  /** Who drives the lights, from 0x8071 function 5. Host mode (3) is PeriHub's own while it drives
   * them (`live.host`), another program's otherwise (issue #30). */
  function controlText(control: number, host: boolean): string {
    if (control === 0) return t("devices.logitech.controlSelf", { kind });
    if (control === 3) return host ? "PeriHub" : t("devices.logitech.controlProgram");
    return t("devices.logitech.controlMode", { n: control });
  }

  const BACKLIGHT_MODES: [keyof NonNullable<UnsupportedReceiverDevice["backlight"]>, MessageKey][] = [
    ["automatic", "devices.logitech.modeAutomatic"],
    ["temporary", "devices.logitech.modeTemporary"],
    ["permanent", "devices.logitech.modePermanent"],
  ];

  function seconds(s: number): string {
    if (s >= 0xffff) return t("devices.lights.memNever");
    if (s < 60) return t("devices.logitech.sec", { s });
    const rest = s % 60;
    return rest ? t("devices.logitech.minSec", { m: Math.floor(s / 60), s: rest }) : t("devices.logitech.min", { m: Math.floor(s / 60) });
  }

  function batteryText(b: NonNullable<LogitechLive["battery"]>): string {
    if (b.state === "full") return t("devices.logitech.charged");
    const charging = b.state === "charging";
    if (b.estimated) return charging ? t("devices.logitech.aboutCharging", { percent: b.percent }) : t("devices.logitech.about", { percent: b.percent });
    return charging ? t("devices.logitech.percentCharging", { percent: b.percent }) : t("devices.logitech.percent", { percent: b.percent });
  }

  /** The line under the name. */
  const subline = $derived(
    device && receiver?.direct
      ? t(open ? "devices.logitech.subDirect" : closed ? "devices.logitech.subDirectClosed" : "devices.logitech.subDirectSilent", { kind: kindName(device.kind), receiver: receiver.name })
      : device && receiver
        ? t(open ? "devices.logitech.subVia" : "devices.logitech.subViaAsleep", { kind: kindName(device.kind), receiver: receiver.name, slot: device.slot })
        : t("devices.logitech.notConnected"),
  );
  /** A keyboard whose lights PeriHub drives: the colour of each key in the look it shows, by HID usage, and the
   * colour of the keys' zone where its effect has one (a fixed colour, breathing, ripple; black when off). */
  const shownLook = $derived.by(() => {
    const look = live?.host?.look;
    if (!look || !device?.lighting) return null;
    const keysZone = device.lighting.effects?.zones.find((z) => z.location === 1);
    const zone = look.zones.find((z) => z.zone === keysZone?.index);
    const zoneColor = !zone ? null : zone.effect === EFFECT.off ? "#000000" : zone.color;
    const keys = new Map<number, string>();
    for (const [id, color] of look.keys) {
      const usage = logitechKeyUsage(id);
      if (usage !== null) keys.set(usage, color);
    }
    return { keys, zoneColor };
  });
  const keyLed = (cap: KeyCap) => shownLook?.keys.get(cap.usage) ?? shownLook?.zoneColor ?? null;

  const metrics = $derived.by(() => {
    const m: { label: string; value: string; title?: string; tone?: "accent" | "warn" }[] = [];
    if (live?.battery) m.push({ label: t("devices.common.battery"), value: batteryText(live.battery), title: t("devices.logitech.batteryTitle") });
    if (live?.dpi) m.push({ label: t("devices.logitech.dpiNow"), value: `${live.dpi}`, title: t("devices.logitech.dpiNowTitle"), tone: "accent" });
    return m;
  });
</script>

<DeviceHead
  title={logitechName(name)}
  sub={subline}
  status={device && receiver && found
    ? experimental
      ? { kind: "experimental", label: t("devices.peripheral.statusExperimental") }
      : { kind: "readonly", label: closed ? t(sharedTyping ? "shell.status.closedTyping" : "shell.status.notOpened") : t("devices.peripheral.statusReadOnly") }
    : null}
  {metrics}
/>

{#if device && receiver && found}
  <ExperimentalNotice
    lead={experimental ? t("devices.peripheral.leadExperimental") : closed ? t("devices.logitech.leadClosed") : receiver.direct ? t("devices.peripheral.leadReadOnly") : t("devices.logitech.leadNotSupported")}
    summary={experimental ? t("devices.peripheral.summaryEditable") : t(closed ? "devices.logitech.summaryClosed" : "devices.logitech.summaryReads")}
  >
    {#snippet actions()}
      <DeviceTestReport compact fields={(version, system) => receiverTest(receiver!, device!, version, system, live)} />
    {/snippet}
    {#if changeable}
      <b>{t("devices.peripheral.experimental")}</b> {t(live?.controls_changeable ? "devices.logitech.noticeControls" : "devices.logitech.noticeDpi", { name, kind })}
    {:else if drivable}
      <b>{t("devices.peripheral.experimental")}</b> {t("devices.logitech.noticeLights", { name, kind })}
    {:else if hasGkeys}
      <b>{t("devices.peripheral.experimental")}</b> {t("devices.logitech.noticeGkeys", { name, kind })}
    {:else if live?.controls_changeable}
      <b>{t("devices.peripheral.experimental")}</b> {t(live.fn_keys_only ? (live.controls?.backlight ? "devices.logitech.noticeFnBacklight" : "devices.logitech.noticeFn") : "devices.logitech.noticeWheels", { name, kind })}
    {:else if sharedTyping}
      {t("devices.logitech.sharedKeyboard")}
    {:else if receiver.direct}
      <b>{t("devices.logitech.readOnlyBold")}</b> {t("devices.logitech.noticeDirect", { name, receiver: receiver.name })}
      {#if !open && device.read_errors.length}
        {t(closed ? "devices.logitech.notOpened" : "devices.logitech.notAnswered", { error: device.read_errors[0] })}
      {/if}
    {:else}
      <b>{t("devices.logitech.notSupportedBold")}</b> {t("devices.logitech.noticeUnsupported", { name, kind })}
    {/if}
  </ExperimentalNotice>

  {#if device.kind === 0}
    <KeyboardDeck
      name={logitechName(name)}
      deviceKey={logitechLayoutKey(receiver, device)}
      device={device.layout}
      g815={receiver.direct && receiver.product_id === 0xc33f}
      detected={logitechSize(device)}
      led={shownLook ? keyLed : undefined}
      note={shownLook ? t("devices.kb.coloursShown") : t("devices.kb.coloursUnknown")}
    />
  {/if}

  {#each programs as program (program)}
    <div class="notice error program" role="alert">
      <b>{t("devices.logitech.programRunning", { program })}</b> {t("devices.logitech.programBody", { name })}
    </div>
  {/each}

  <DeviceStage mouse={device.kind === 3} productId={receiver.direct ? receiver.product_id : device.wireless_id}>
  <div class="dev-grid">
    <div class="dev-col">
      {#if changeable && device.dpi}
        <Section title={t("devices.logitech.dpiTitle")} note={t("devices.logitech.dpiNote", { kind })}>
          {#snippet why()}
            {t("devices.logitech.dpiWhy", { kind })}
          {/snippet}
          {#if !open}
            <p class="muted">{t("devices.logitech.asleepDpi", { name })}</p>
          {:else}
            <div class="row dpi">
              {#if device.dpi.list.length}
                <select bind:value={dpi} disabled={!!busy} aria-label="DPI">
                  {#each device.dpi.list as value (value)}<option {value}>{value}</option>{/each}
                </select>
              {:else}
                <input
                  type="number"
                  aria-label="DPI"
                  min={device.dpi.min}
                  max={device.dpi.max}
                  step={device.dpi.step || 1}
                  bind:value={dpi}
                  disabled={!!busy}
                />
              {/if}
              <button class="primary" disabled={!!busy || dpi === null || dpi === live?.dpi || readOnly.on} onclick={apply}>{t("devices.logitech.setDpi")}</button>
              {#if live?.saved_dpi}
                <button disabled={!!busy || readOnly.on} onclick={reset}>{t("devices.logitech.backToOwn")}</button>
              {/if}
              <span class="grow"></span>
              {#if busy}
                <span class="muted small" role="status">{busy}</span>
              {:else if message}
                <span class="saved small" role="status">{message}</span>
              {/if}
            </div>
            {#if live?.saved_dpi}
              <p class="small muted">{t("devices.logitech.setsEvery", { dpi: live.saved_dpi, name })}</p>
            {/if}
            {#if sandboxed}
              <p class="small muted">
                {t("devices.logitech.flatpak")}
              </p>
            {/if}
            {#if asking}
              <div class="ask col">
                <p>
                  <b>{t("devices.logitech.askDpi", { name })}</b> {t("devices.logitech.askDpiBody", { kind })}
                </p>
                <NoWarranty device={logitechName(name)} bind:accepted={understood} />
                <div class="row end">
                  <button onclick={() => ((asking = false), (understood = false))}>{t("devices.qmk.cancel")}</button>
                  <button class="primary" disabled={!understood || readOnly.on} onclick={confirm}>{t("devices.logitech.setDpi")}</button>
                </div>
              </div>
            {/if}
            {#if error}<div class="notice error" role="alert">{error}</div>{/if}
          {/if}
        </Section>
      {/if}

      {#if live?.controls}
        <LogitechControls receiverId={receiver.product_id} slot={device.slot} {name} {kind} {live} {open} changed={refresh} />
      {/if}

      {#if device.lighting}
        {@const lighting = device.lighting}
        {@const now = live?.lighting}
        {#if drivable}
          <Section title={t("devices.peripheral.lighting")} note={t("devices.peripheral.statusExperimental")}>
            {@render lightsBody(lighting, now)}
          </Section>
        {:else}
          <Section title={t("devices.peripheral.lighting")} note={t("devices.logitech.lightingReadOnly")} noteKind="readonly">
            {#snippet why()}
              {t("devices.logitech.lightingWhy", { kind })}
            {/snippet}
            {@render lightsBody(lighting, now)}
          </Section>
        {/if}
      {/if}
      {#if hasGkeys}
        <Section title={t("devices.keyGroup.gKeys")} note={t("devices.gkeys.note")}>
          {#if !open}
            <p class="muted">{t("devices.gkeys.asleep", { name })}</p>
          {:else if live?.gkeys}
            <LogitechGKeys receiverId={receiver!.product_id} device={device!} {live} changed={refresh} />
          {:else}
            <p class="muted">{t("devices.gkeys.reading")}</p>
          {/if}
        </Section>
      {/if}
    </div>

    <div class="dev-col">
      <Section title={t("devices.logitech.whatItCanDo")}>
        {#if found.named.length}
          <ul>
            {#each found.named as capability (capability)}<li>{capability}</li>{/each}
          </ul>
        {:else}
          <p class="muted">{t("devices.logitech.noneKnown")}</p>
        {/if}
        {#if found.others}
          <p class="small muted">
            {t("devices.logitech.moreFeatures", { count: found.others })}
          </p>
        {/if}
      </Section>

      <Section title={t("devices.logitech.whatRead")}>
        <dl>
          <dt>{t("devices.common.firmware")}</dt><dd>{device.firmware.join(", ") || t("devices.common.notRead")}</dd>
          <dt>HID++</dt><dd>{device.protocol}</dd>
          {#if device.dpi}<dt>{t("devices.logitech.dpiAccepts")}</dt><dd>{dpiText(device.dpi)}</dd>{/if}
          {#if device.pointer}<dt>{t("devices.logitech.sensorResolution")}</dt><dd>{device.pointer.dpi} DPI</dd>{/if}
          {#if device.scrolling}
            <dt>{t("devices.logitech.scrollWheel")}</dt>
            <dd>{t("devices.logitech.scrollWheelBody", { ratchets: device.scrolling.ratchets_per_turn, lines: device.scrolling.lines_per_step })}</dd>
          {/if}
          {#if device.report_rates_hz?.length}
            <dt>{t("devices.logitech.pollingRates")}</dt><dd>{device.report_rates_hz.map((hz) => `${hz} Hz`).join(", ")}</dd>
          {:else if device.report_rates_ms.length}
            <dt>{t("devices.logitech.pollingRates")}</dt><dd>{device.report_rates_ms.map(reportRateLabel).join(", ")}</dd>
          {/if}
          {#if device.easy_switch}
            <dt>Easy-Switch</dt>
            <dd>{t("devices.logitech.easySwitch", { hosts: device.easy_switch.hosts, current: device.easy_switch.current + 1 })}</dd>
          {/if}
          {#if device.backlight}
            {@const now = live?.controls?.backlight}
            {@const b = now ? { ...device.backlight, enabled: now.on, level: now.level } : device.backlight}
            <dt>{t("devices.logitech.backlight")}</dt>
            <dd>
              {b.enabled ? t("devices.logitech.on") : t("devices.logitech.off")}{b.levels ? t("devices.logitech.levelOf", { level: b.level, levels: b.levels }) : ""}
              {#if BACKLIGHT_MODES.some(([key]) => b[key])}
                <span class="muted">{t("devices.logitech.modes", { modes: BACKLIGHT_MODES.filter(([key]) => b[key]).map(([, label]) => t(label)).join(", ") })}</span>
              {/if}
              {#if b.hands_out_s || b.hands_in_s || b.powered_s}
                <span class="muted">{t("devices.logitech.staysLit", { out: b.hands_out_s, near: b.hands_in_s, power: b.powered_s })}</span>
              {/if}
            </dd>
          {/if}
          {#if device.onboard}
            <dt>{t("devices.logitech.onboard")}</dt>
            <dd>
              {t("devices.logitech.onboardBody", { count: device.onboard.profile_count, format: device.onboard.profile_format, size: device.onboard.sector_size })}
            </dd>
          {/if}
        </dl>
        {#if device.read_errors.length}
          <p class="small muted">{t("devices.corsair.couldNotRead", { errors: device.read_errors.join("; ") })}</p>
        {/if}
      </Section>
    </div>
  </div>
  </DeviceStage>

  <!-- Linux only: the way to remove the optional rule that opened the receiver. -->
  {#if receiver.unifying && !navigator.userAgent.includes("Windows")}
    <section class="card"><UnifyingPermission {receiver} /></section>
  {/if}
{:else}
  <div class="notice info">
    {t("devices.logitech.notConnectedBody")}
  </div>
{/if}

{#snippet lightsBody(lighting: NonNullable<UnsupportedReceiverDevice["lighting"]>, now: LogitechLive["lighting"] | undefined)}
  {@const kept = live?.light_memory?.current}
  <dl>
    {#if lighting.brightness}
      <dt>{t("devices.lighting.brightness")}</dt>
      <dd>
        {#if now?.brightness != null}{t(now.on === false ? "devices.logitech.brightnessOff" : "devices.logitech.brightnessOf", { value: now.brightness, max: lighting.brightness.max })}
        {:else}{t("devices.logitech.range", { min: lighting.brightness.min, max: lighting.brightness.max })}{/if}
        {#if lighting.brightness.steps}<span class="muted">{t("devices.logitech.levelsOnKey", { n: lighting.brightness.steps })}</span>{/if}
      </dd>
    {/if}
    {#if now?.control != null}<dt>{t("devices.logitech.drivenBy")}</dt><dd>{controlText(now.control, !!live?.host)}</dd>{/if}
    {#each lighting.effects?.zones ?? [] as zone (zone.index)}
      <dt>{zoneName(zone.location, device!.kind)}</dt>
      <dd>{[...new Set(zone.effects.map((e) => effectName(e.id)))].join(", ") || t("devices.logitech.noEffects")}</dd>
    {/each}
    {#if lighting.keys.length}<dt>{t("devices.logitech.perKey")}</dt><dd>{t("devices.logitech.keysN", { n: lighting.keys.length })}</dd>{/if}
    {#each [["devices.logitech.startupEffect", kept?.startup ?? lighting.effects?.startup], ["devices.logitech.shutdownEffect", kept?.shutdown ?? lighting.effects?.shutdown]] as const as [label, effect] (label)}
      {#if effect}
        <dt>{t(label)}</dt>
        <dd class="row colors">
          {effect.enabled ? t("devices.logitech.on") : t("devices.logitech.off")}
          {#each effect.colors as color, i (i)}<span class="swatch" style:background={color} title={color}></span>{/each}
        </dd>
      {/if}
    {/each}
    {#if (kept?.idle_s ?? lighting.effects?.idle_s) != null}
      {@const idle = (kept?.idle_s ?? lighting.effects?.idle_s)!}
      {@const sleep = kept?.sleep_s ?? lighting.effects?.sleep_s}
      <dt>{t("devices.logitech.idle")}</dt>
      <dd>
        {sleep != null
          ? t("devices.logitech.dimsAfterOff", { idle: seconds(idle), sleep: seconds(sleep) })
          : t("devices.logitech.dimsAfter", { idle: seconds(idle) })}
      </dd>
    {/if}
    {#if lighting.layout != null}<dt>{t("devices.layoutBar.layoutName")}</dt><dd>{layoutName(lighting.layout)}</dd>{/if}
  </dl>
  {#if lighting.errors.length}
    <p class="small muted">{t("devices.corsair.couldNotRead", { errors: lighting.errors.join("; ") })}</p>
  {/if}
  {#if drivable}
    {#if !open}
      <p class="muted">{t("devices.logitech.asleepLights", { name })}</p>
    {:else}
      <LogitechLights receiverId={receiver!.product_id} device={device!} {live} changed={refresh} />
    {/if}
  {/if}
{/snippet}

<style>
  .program {
    margin-bottom: 18px;
  }

  .saved {
    color: var(--ok);
  }

  .dpi {
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }

  .dpi input {
    width: 110px;
  }

  .ask {
    gap: 10px;
    margin-top: 4px;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
  }

  ul {
    margin: 0;
    padding-left: 20px;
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
    margin: 0;
  }

  .colors {
    gap: 6px;
    align-items: center;
  }

  .swatch {
    width: 14px;
    height: 14px;
    border-radius: 4px;
    border: 1px solid var(--line);
  }
</style>
