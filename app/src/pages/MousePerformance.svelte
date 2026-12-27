<script lang="ts">
  import { onDestroy } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { api, debounce, type MouseInfo, type ProfileSettings } from "../lib/api";
  import { reportRateLabel } from "../lib/keys";
  import Term from "../components/Term.svelte";

  interface Props {
    info: MouseInfo;
    settings: ProfileSettings;
    onpreview: () => void;
    /** Level the mouse is using now, if this profile is the active one. */
    activeLevel?: number | null;
    /** Polling interval already saved in this profile, kept selectable even if 0x8060 omits it (issue #363). */
    savedRateMs?: number | null;
  }

  let { info, settings = $bindable(), onpreview, activeLevel = null, savedRateMs = null }: Props = $props();

  const caps = $derived(info.dpi);
  const rateOptions = $derived.by(() => {
    if (!info.report_rates_ms.length) return [];
    const rates = new Set(info.report_rates_ms);
    if (info.receiver && info.product_id === 0x4074 && rates.size === 1 && rates.has(8) && savedRateMs === 1) rates.add(1);
    return [...rates].sort((a, b) => a - b);
  });
  const MAX_LEVELS = 5;
  // Profile format 10 (issue #490): apply_format10 refuses another number of levels, and saves one rate for both connections.
  const format10 = $derived(info.onboard.profile_format === 10 && info.writable);

  const snap = (value: number) => {
    // Values that are not evenly spaced come as a list: the nearest one.
    if (caps.list.length) return caps.list.reduce((best, v) => (Math.abs(v - value) < Math.abs(best - value) ? v : best));
    const step = caps.step || 1;
    const snapped = Math.round((value - caps.min) / step) * step + caps.min;
    return Math.min(caps.max, Math.max(caps.min, snapped));
  };

  const preview = debounce((dpi: number) => {
    // Marked before sending, so that reverting also covers a preview on its way.
    onpreview();
    api.previewDpi(dpi).catch(() => {});
  }, 150);

  function setLevel(i: number, value: number) {
    settings.dpi_levels[i] = snap(value);
    preview(settings.dpi_levels[i]);
  }

  function addLevel() {
    const last = settings.dpi_levels[settings.dpi_levels.length - 1] ?? 800;
    settings.dpi_levels.push(snap(Math.min(caps.max, last * 2)));
  }

  function removeLevel(i: number) {
    settings.dpi_levels.splice(i, 1);
    const n = settings.dpi_levels.length;
    if (settings.default_dpi_index >= n) settings.default_dpi_index = n - 1;
    if (settings.shift_dpi_index >= n) settings.shift_dpi_index = 0;
  }

  // Logarithmic slider scale: more precision at low DPI, the values people actually use.
  const toSlider = (dpi: number) => Math.log(dpi / caps.min) / Math.log(caps.max / caps.min);
  const fromSlider = (x: number) => caps.min * Math.pow(caps.max / caps.min, x);
  onDestroy(() => preview.cancel());
</script>

<div class="sections">
  <section class="section">
    <div class="section-head">
      <h2><Term term="dpi">{t("mouse.perf.dpiLevels")}</Term></h2>
      <span class="muted small mono">{caps.step ? t("mouse.perf.range", { min: caps.min, max: caps.max, step: caps.step }) : `${caps.min}–${caps.max} DPI`}</span>
    </div>
    <p class="muted small section-desc">
      {t("mouse.perf.desc")}
    </p>

    <div class="dpi-head">
      <span class="small muted">{t("mouse.perf.stage")}</span>
      <span class="small muted">{t("mouse.perf.dpi")}</span>
      <span></span>
      <span class="small muted center">{t("mouse.perf.default")}</span>
      <span class="small muted center"><Term term="sniper">{t("mouse.perf.sniper")}</Term></span>
      <span></span>
    </div>
    <div class="dpi-list">
      {#each settings.dpi_levels as dpi, i (i)}
        <div class="dpi-row" class:current={i === activeLevel}>
          <span class="level" class:current={i === activeLevel}>
            <strong>{i + 1}</strong>
            {#if i === activeLevel}<span class="small">{t("mouse.perf.now")}</span>{/if}
          </span>
          <input
            type="number"
            class="mono"
            min={caps.min}
            max={caps.max}
            step={caps.step || 1}
            value={dpi}
            onchange={(e) => setLevel(i, Number((e.target as HTMLInputElement).value))}
          />
          <input
            type="range"
            min="0"
            max="1"
            step="0.001"
            value={toSlider(dpi)}
            oninput={(e) => setLevel(i, fromSlider(Number((e.target as HTMLInputElement).value)))}
          />
          <input class="center" type="radio" name="default-dpi" checked={settings.default_dpi_index === i}
            onchange={() => (settings.default_dpi_index = i)} />
          <input class="center" type="radio" name="shift-dpi" checked={settings.shift_dpi_index === i}
            disabled={!info.onboard.has_dpi_shift} onchange={() => (settings.shift_dpi_index = i)} />
          <button class="ghost" disabled={format10 || settings.dpi_levels.length <= 1} onclick={() => removeLevel(i)} aria-label={t("mouse.perf.remove")}>✕</button>
        </div>
      {/each}
    </div>
    <div class="add-row">
      <button disabled={format10 || settings.dpi_levels.length >= MAX_LEVELS} onclick={addLevel}>{t("mouse.perf.add")}</button>
    </div>
    {#if format10}
      <p class="muted small" data-testid="levels-fixed">{t("mouse.perf.levelsFixed")}</p>
    {/if}
  </section>

  <section class="section">
    <div class="section-head">
      <h2><Term term="polling">{t("mouse.perf.pollingRate")}</Term></h2>
      <span class="muted small">{t("mouse.perf.pollingSub")}</span>
    </div>
    <p class="muted small section-desc">{t("mouse.perf.pollingRec")}</p>
    {#if typeof info.bluetooth === "number"}
      <div class="notice info" data-testid="polling-bluetooth">{t("mouse.perf.pollingBluetooth")}</div>
    {/if}
    {#if format10}
      <p class="muted small" data-testid="polling-both">{t("mouse.perf.pollingBoth")}</p>
    {/if}
    {#if rateOptions.length > 0}
      <div class="segmented mono">
        {#each rateOptions as ms (ms)}
          <button class:active={settings.report_rate_ms === ms} onclick={() => (settings.report_rate_ms = ms)}>
            {reportRateLabel(ms)}
          </button>
        {/each}
      </div>
    {:else}
      <div class="notice info">
        {t("mouse.perf.pollingFixed")}
        {#if settings.report_rate_hz}{t("mouse.perf.pollingUses", { hz: settings.report_rate_hz })}{/if}
      </div>
    {/if}
  </section>
</div>

<style>
  .sections {
    display: flex;
    flex-direction: column;
  }

  .section {
    padding: 16px 0;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .section:first-child {
    padding-top: 0;
  }

  .section:last-child {
    border-bottom: none;
  }

  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .section-desc {
    margin-bottom: 4px;
  }

  .mono {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-variant-numeric: tabular-nums;
  }

  .dpi-head,
  .dpi-row {
    display: grid;
    /* The slider takes what is left: with a plain 1fr its own minimum width pushed the radio buttons and the
       remove button out of the row, away from their headings. */
    grid-template-columns: 48px 88px minmax(60px, 1fr) 56px 56px 28px;
    align-items: center;
    gap: 10px;
  }

  .dpi-head {
    padding: 0 12px;
  }

  .dpi-list {
    display: flex;
    flex-direction: column;
  }

  .dpi-row {
    padding: 8px 12px;
    border-top: 1px solid var(--line);
  }

  .dpi-row.current {
    background: var(--selection);
  }

  .level {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }

  .level.current {
    flex-wrap: wrap;
    gap: 0 4px;
    line-height: 1.15;
    color: var(--accent);
  }

  .level.current .small { white-space: nowrap; font-size: 11px; }

  .dpi-row input[type="number"] {
    width: 100%;
    text-align: right;
  }

  .dpi-row input[type="range"] {
    width: 100%;
    min-width: 0;
  }

  .center {
    justify-self: center;
    text-align: center;
  }

  .add-row {
    margin-top: 4px;
  }

  .segmented {
    align-self: flex-start;
  }
</style>
