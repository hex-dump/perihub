<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { currentLanguage, t } from "../lib/i18n/index.svelte";
  import {
    api,
    COLOR_LED_EFFECTS,
    debounce,
    errorText,
    type LedEffect,
    type LedZone,
    type MouseInfo,
    type ProfileSettings,
  } from "../lib/api";
  import { ledZoneName } from "../lib/keys";
  import {
    calibratedCyclePeriodMs,
    cancelPendingCycleCalibration,
    isCycleCalibrationInvalid,
    isCycleCalibrationPending,
    resetCycleCalibration,
    tapCycleRed,
  } from "../lib/cycleCalibration.svelte";
  import { adjustPhysicalLedColor, supportsPhysicalLedAdjustment } from "../lib/ledColorAdjust";
  import { effectName, swLedKind, swLedMode, swLedModes } from "../lib/logitechFeatures";

  interface Props {
    info: MouseInfo;
    settings: ProfileSettings;
    onpreview: () => void;
  }

  let { info, settings = $bindable(), onpreview }: Props = $props();
  let error = $state<string | null>(null);

  type Mode = LedEffect["mode"];
  // HID++ effect codes: 0 off, 1 fixed, 10 breathing, 3 color cycle. The `saved` ones are offered only on a zone whose
  // profile holds them (`saved_effects`), not because the mouse lists them; two have the names Logitech gives them.
  const MODES: { mode: Exclude<Mode, "raw">; id: number; label: string; saved?: true }[] = [
    { mode: "off", id: 0, get label() { return t("mouse.light.mode.off"); } },
    { mode: "fixed", id: 1, get label() { return t("mouse.light.mode.fixed"); } },
    { mode: "breathing", id: 10, get label() { return t("mouse.light.mode.breathing"); } },
    { mode: "cycle", id: 3, get label() { return t("mouse.light.mode.cycle"); } },
    { mode: "wave", id: 4, saved: true, get label() { return t("mouse.light.mode.wave"); } },
    { mode: "pulsar_point", id: 0x0f, saved: true, label: "Pulsar Point" },
    { mode: "neutron_null", id: 0x10, saved: true, label: "Neutron Null" },
  ];

  /** A zone the editor shows: the profile has its LED slot. */
  type SlotZone = LedZone & { slot: number };
  const inProfile = (z: LedZone): z is SlotZone => z.slot !== null && z.slot < settings.leds.length;
  const zones = $derived(info.led_zones.filter(inProfile));
  /** Zones the mouse reports whose profile slot PeriHub does not know: listed, not edited. */
  const others = $derived(info.led_zones.filter((z) => !inProfile(z)));
  /** Zones of 0x8070 are previewed in the mouse's RAM; PeriHub never sends 0x8071 anything but reads. */
  const previewable = (z: LedZone) => z.feature === COLOR_LED_EFFECTS;
  const modesOf = (zone: LedZone) => MODES.filter((m) => (m.saved ? (zone.saved_effects ?? []) : zone.effects).includes(m.id));
  const supports = (zone: LedZone, effect: LedEffect) => modesOf(zone).some((m) => m.mode === effect.mode);
  /** The modes every zone can show: the only ones offered while the zones are in sync. */
  const sharedModes = $derived(MODES.filter((m) => zones.every((z) => modesOf(z).includes(m))));
  const same = (a: LedEffect, b: LedEffect) => JSON.stringify(a) === JSON.stringify(b);

  /**
   * In sync, one card sets every zone at once, so breathing and color cycle start together and pulse
   * in step. Out of sync, each zone keeps its own effect. A profile opens in sync when all its zones
   * already show the same effect.
   */
  let synced = $state(false);
  const canSync = $derived(zones.length > 1 && sharedModes.length > 0);

  /** Full-brightness version of each zone's fixed color while its slider is moved, to avoid drift. */
  let fullColors: Record<number, string> = {};
  /** Initial raw color and slider amount (0-100%) per zone while adjusting for the physical LED. */
  let colorAdjust = $state<Record<number, { anchor: string; amount: number }>>({});
  const hasPhysicalLedAdjust = $derived(supportsPhysicalLedAdjustment(info));
  const activeSyncedCyclePeriodMs = $derived.by(() => {
    if (!hasPhysicalLedAdjust || !synced || !zones[0]) return null;
    const effect = settings.leds[zones[0].slot];
    return effect?.mode === "cycle" ? effect.period_ms : null;
  });
  const calibratedCycleMs = $derived(activeSyncedCyclePeriodMs !== null ? calibratedCyclePeriodMs(activeSyncedCyclePeriodMs) : null);
  const pendingCycleCalibration = $derived(activeSyncedCyclePeriodMs !== null && isCycleCalibrationPending(activeSyncedCyclePeriodMs));
  const invalidCycleCalibration = $derived(activeSyncedCyclePeriodMs !== null && isCycleCalibrationInvalid(activeSyncedCyclePeriodMs));

  $effect.pre(() => {
    void settings;
    void info.product_id;
    void info.receiver;
    void info.bluetooth;
    untrack(() => {
      fullColors = {};
      colorAdjust = {};
      cancelPendingCycleCalibration();
      const first = zones[0] ? settings.leds[zones[0].slot] : undefined;
      synced = canSync && !!first && first.mode !== "raw" && zones.every((z) => same(settings.leds[z.slot], first));
    });
  });

  $effect(() => {
    void activeSyncedCyclePeriodMs;
    untrack(() => cancelPendingCycleCalibration());
  });

  // Effects waiting to be previewed, by zone number: an edit of another zone within the wait is sent too.
  // Batches go one after the other, in the order they were made.
  let destroyed = false;
  const waiting = new Map<number, LedEffect>();
  let sending = Promise.resolve();
  const flush = debounce(() => {
    const batch = [...waiting];
    waiting.clear();
    // Marked before sending, so that reverting also covers a preview on its way.
    onpreview();
    sending = sending.then(async () => {
      try {
        for (const [zone, effect] of batch) {
          if (destroyed) return;
          await api.previewLed(zone, effect);
        }
        error = null;
      } catch (e) {
        error = errorText(e);
      }
    });
  }, 120);

  function set(targets: SlotZone[], effect: LedEffect) {
    for (const z of targets) {
      settings.leds[z.slot] = { ...effect };
      delete fullColors[z.slot];
      delete colorAdjust[z.slot];
      if (previewable(z)) waiting.set(z.index, { ...effect });
    }
    if (waiting.size > 0) flush();
  }

  /** The zones an edit made on `zone`'s card goes to. */
  const targets = (zone: SlotZone) => (synced ? zones : [zone]);

  function colorOf(effect: LedEffect): string {
    return effect.mode === "fixed" || effect.mode === "breathing" ? effect.color : "#ff5200";
  }

  function changeMode(zone: SlotZone, mode: Mode) {
    const current = settings.leds[zone.slot];
    const color = colorOf(current);
    // Logitech's software saves 5 seconds in the profiles of a mouse with 0x8071.
    const period = "period_ms" in current ? current.period_ms : previewable(zone) ? 4000 : 5000;
    const brightness = "brightness" in current ? current.brightness : 100;
    switch (mode) {
      case "off": return set(targets(zone), { mode: "off" });
      case "fixed": return set(targets(zone), { mode: "fixed", color });
      case "breathing": return set(targets(zone), { mode: "breathing", color, period_ms: period, brightness });
      case "cycle": return set(targets(zone), { mode: "cycle", period_ms: period, brightness });
      case "wave":
      case "pulsar_point":
      case "neutron_null": return set(targets(zone), { mode });
    }
  }

  function patch(zone: SlotZone, change: Partial<{ color: string; period_ms: number; brightness: number }>) {
    set(targets(zone), { ...$state.snapshot(settings.leds[zone.slot]), ...change } as LedEffect);
  }

  /**
   * Turning sync on gives every zone the first effect they can all show; with none (an effect set by
   * another program) nothing is sent until a mode is picked. Turning it off sends nothing.
   */
  function setSynced(on: boolean) {
    synced = on;
    colorAdjust = {};
    if (!on) return;
    const effect = zones
      .map((z) => $state.snapshot(settings.leds[z.slot]) as LedEffect)
      .find((e) => e.mode !== "raw" && zones.every((z) => supports(z, e)));
    if (effect && zones.some((z) => !same(settings.leds[z.slot], effect))) set(zones, effect);
  }

  // Fixed colors have no brightness setting in the mouse, so brightness scales the color itself.
  const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  const toHex = (rgb: number[]) => "#" + rgb.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");

  /** Brightness of a fixed color in percent: its brightest channel. */
  function fixedBrightness(color: string): number {
    return Math.max(1, Math.round((Math.max(...channels(color)) / 255) * 100));
  }

  function setFixedBrightness(zone: SlotZone, color: string, percent: number) {
    const rgb = channels(color);
    const max = Math.max(...rgb);
    const full = fullColors[zone.slot] ?? (max === 0 ? "#ffffff" : toHex(rgb.map((v) => (v * 255) / max)));
    patch(zone, { color: toHex(channels(full).map((v) => (v * percent) / 100)) });
    fullColors[zone.slot] = full;
  }

  function adjustAmount(zone: SlotZone): number {
    return colorAdjust[zone.slot]?.amount ?? 0;
  }

  function setPhysicalLedAdjust(zone: SlotZone, color: string, amount: number) {
    const anchor = colorAdjust[zone.slot]?.anchor ?? color;
    patch(zone, { color: adjustPhysicalLedColor(anchor, amount) });
    if (amount > 0) {
      colorAdjust[zone.slot] = { anchor, amount };
    }
  }

  /** The cards on screen: one for all the zones in sync, one per zone otherwise. */
  const zoneName = (zone: LedZone) => ledZoneName(info.product_id, zone.location);
  const cards = $derived(
    synced && zones.length > 0
      ? [{ zone: zones[0], title: t("mouse.light.allZones"), subtitle: new Intl.ListFormat(currentLanguage(), { type: "conjunction" }).format(zones.map(zoneName)), modes: sharedModes }]
      : zones.map((zone) => ({
          zone,
          title: zoneName(zone),
          subtitle: "",
          modes: modesOf(zone),
        })),
  );

  /** A saved effect in words, for the zones PeriHub only shows. */
  function describe(e: LedEffect): string {
    const s = (ms: number) => `${(ms / 1000).toFixed(1)} s`;
    switch (e.mode) {
      case "off": return t("mouse.light.d.off");
      case "fixed": return t("mouse.light.d.fixed", { color: e.color });
      case "breathing": return t("mouse.light.d.breathing", { color: e.color, period: s(e.period_ms), brightness: e.brightness });
      case "cycle": return t("mouse.light.d.cycle", { period: s(e.period_ms), brightness: e.brightness });
      case "wave":
      case "pulsar_point":
      case "neutron_null": return MODES.find((m) => m.mode === e.mode)!.label;
      case "raw": return t("mouse.light.d.raw", { code: e.bytes[0].toString(16).padStart(2, "0") });
    }
  }

  const num = (e: Event) => Number((e.target as HTMLInputElement).value);
  onDestroy(() => {
    destroyed = true;
    flush.cancel();
    cancelPendingCycleCalibration();
  });
</script>

<div class="col gap">
  {#if zones.some(previewable)}
    <p class="muted small">
      {t("mouse.light.preview")}
      {t("mouse.light.previewActive")}
    </p>
  {/if}
  {#if zones.some((z) => !previewable(z))}
    <p class="muted small">{t("mouse.light.savedOnly")}</p>
  {/if}
  {#if canSync}
    <label class="row small sync">
      <input type="checkbox" checked={synced} onchange={(e) => setSynced((e.target as HTMLInputElement).checked)} />
      <span>
        {t("mouse.light.sync")}
        <span class="muted">
          {synced ? t("mouse.light.syncOn") : t("mouse.light.syncOff")}
        </span>
      </span>
    </label>
  {/if}
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}

  {#each cards as { zone, title, subtitle, modes } (synced ? "all" : zone.index)}
    {@const effect = settings.leds[zone.slot]}
    <div class="card col">
      <h2>{title}</h2>
      {#if subtitle}<p class="muted small">{subtitle}</p>{/if}
      {#if effect.mode === "raw"}
        <p class="muted small">{t("mouse.light.raw")}</p>
      {/if}
      <div class="segmented">
        {#each modes as m (m.mode)}
          <button class:active={effect.mode === m.mode} onclick={() => changeMode(zone, m.mode)}>{m.label}</button>
        {/each}
      </div>

      {#if effect.mode === "fixed"}
        <div class="row sliders">
          <label class="field">
            {t("mouse.light.color")}
            <input type="color" value={effect.color} oninput={(e) => patch(zone, { color: (e.target as HTMLInputElement).value })} />
          </label>
          <label class="field grow">
            {t("mouse.light.brightness", { percent: fixedBrightness(effect.color) })}
            <input type="range" min="1" max="100" step="1" value={fixedBrightness(effect.color)}
              oninput={(e) => setFixedBrightness(zone, effect.color, num(e))} />
          </label>
        </div>
      {:else if effect.mode === "breathing"}
        <label class="field">
          {t("mouse.light.color")}
          <input type="color" value={effect.color} oninput={(e) => patch(zone, { color: (e.target as HTMLInputElement).value })} />
        </label>
      {/if}
      {#if hasPhysicalLedAdjust && (effect.mode === "fixed" || effect.mode === "breathing")}
        <details class="led-adjust">
          <summary class="small muted">{t("mouse.light.ledAdjust.summary")}</summary>
          <div class="col led-adjust-body">
            <label class="field">
              {t("mouse.light.ledAdjust.amount", { percent: adjustAmount(zone) })}
              <input
                type="range"
                min="0"
                max="100"
                step="1"
                value={adjustAmount(zone)}
                oninput={(e) => setPhysicalLedAdjust(zone, effect.color, num(e))}
              />
            </label>
            <p class="small muted led-adjust-meta">
              {t("mouse.light.ledAdjust.result", { hex: effect.color })} · {t("mouse.light.ledAdjust.note")}
            </p>
          </div>
        </details>
      {/if}
      {#if effect.mode === "breathing" || effect.mode === "cycle"}
        <div class="row sliders">
          <label class="field grow">
            {t("mouse.light.duration", { seconds: (effect.period_ms / 1000).toFixed(1) })}
            <input type="range" min="1000" max="20000" step="250" value={effect.period_ms}
              oninput={(e) => patch(zone, { period_ms: num(e) })} />
          </label>
          <label class="field grow">
            {t("mouse.light.brightness", { percent: effect.brightness })}
            <input type="range" min="1" max="100" step="1" value={effect.brightness}
              oninput={(e) => patch(zone, { brightness: num(e) })} />
          </label>
        </div>
        {#if hasPhysicalLedAdjust && synced && effect.mode === "cycle"}
          <details class="led-adjust" ontoggle={(event) => {
            const panel = event.currentTarget;
            if (panel.open) panel.scrollIntoView?.({ block: "center", behavior: "instant" });
            else cancelPendingCycleCalibration();
          }}>
            <summary class="small muted">{t("mouse.light.cycleSync.summary")}</summary>
            <div class="col led-adjust-body">
              <p class="small muted led-adjust-meta">{t("mouse.light.cycleSync.instruction")}</p>
              <div class="row cycle-sync-actions">
                <button type="button" onmousedown={(event) => event.preventDefault()} onclick={() => tapCycleRed(effect.period_ms)}>
                  {t("mouse.light.cycleSync.tap")}
                </button>
                {#if calibratedCycleMs !== null}
                  <button type="button" onmousedown={(event) => event.preventDefault()} onclick={() => resetCycleCalibration(effect.period_ms)}>
                    {t("mouse.light.cycleSync.reset")}
                  </button>
                {/if}
              </div>
              {#if pendingCycleCalibration || invalidCycleCalibration || calibratedCycleMs !== null}
                <p class="small muted led-adjust-meta" role="status" aria-live="polite">
                  {#if pendingCycleCalibration}
                    {t("mouse.light.cycleSync.waiting")}
                  {:else if invalidCycleCalibration}
                    {t("mouse.light.cycleSync.invalid")}
                  {:else if calibratedCycleMs !== null}
                    {t("mouse.light.cycleSync.calibrated", { seconds: (calibratedCycleMs / 1000).toFixed(1) })}
                  {/if}
                </p>
              {/if}
            </div>
          </details>
        {/if}
      {/if}
    </div>
  {:else}
    <div class="notice info">{t("mouse.light.cannot")}</div>
  {/each}
  {#if info.sw_leds?.length}
    <div class="card col">
      <h2>{t("mouse.light.noColour")}</h2>
      <ul class="small zones">
        {#each info.sw_leds as light (light.index)}
          <li>
            <b>{swLedKind(light.kind)}</b> ({t("mouse.light.ledCount", { count: light.count })}): {t("mouse.light.swLine", { shows: swLedMode(light.mode), can: swLedModes(light.modes) })}
          </li>
        {/each}
      </ul>
      <p class="muted small">
        {t("mouse.light.swNote")}
      </p>
    </div>
  {/if}
  {#if others.length}
    <div class="card col">
      <h2>{t("mouse.light.reported")}</h2>
      <ul class="small zones">
        {#each others as z (z.index)}
          <li><b>{zoneName(z)}</b> ({t("mouse.light.location", { n: z.location })}): {z.effects.map((id) => effectName(id)).join(", ") || t("mouse.light.noEffects")}</li>
        {/each}
      </ul>
      <p class="muted small">
        {t("mouse.light.reportedNote", {
          saved: settings.leds.map((e, i) => t("mouse.light.slot", { n: i + 1, effect: describe(e) })).join("; "),
        })}
      </p>
    </div>
  {/if}
</div>

<style>
  .gap {
    gap: 16px;
  }

  .segmented {
    align-self: flex-start;
    flex-wrap: wrap;
  }

  .sync {
    align-self: flex-start;
  }

  input[type="color"] {
    width: 80px;
    height: 36px;
    padding: 2px;
  }

  .sliders {
    gap: 30px;
  }

  .zones {
    margin: 0;
    padding-left: 18px;
  }

  .led-adjust summary {
    cursor: pointer;
    width: fit-content;
  }

  .led-adjust-body {
    margin-top: 8px;
    gap: 8px;
  }

  .led-adjust-meta {
    margin: 0;
  }

  .cycle-sync-actions {
    gap: 8px;
    flex-wrap: wrap;
  }
</style>
