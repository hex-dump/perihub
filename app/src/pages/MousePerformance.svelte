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
  let picked = $state<number | null>(null);
  const shown = $derived(Math.min(picked ?? activeLevel ?? settings.default_dpi_index, settings.dpi_levels.length - 1));
  onDestroy(() => preview.cancel());
</script>

<section>
  <h2><Term term="dpi">DPI</Term></h2>
  <div class="levels">
    {#each settings.dpi_levels as dpi, i (i)}
      <button class="level mono" class:on={i === shown} aria-pressed={i === shown} onclick={() => (picked = i)}>
        {dpi}
        <span>{i === settings.default_dpi_index ? "●" : i === settings.shift_dpi_index && info.onboard.has_dpi_shift ? "◎" : ""}</span>
      </button>
    {/each}
    {#if !format10 && settings.dpi_levels.length < MAX_LEVELS}
      <button class="level" onclick={addLevel} aria-label={t("mouse.perf.add")} title={t("mouse.perf.add")}>+</button>
    {/if}
  </div>
  <div class="tune">
    <input type="range" min="0" max="1" step="0.001" aria-label="DPI" value={toSlider(settings.dpi_levels[shown])}
      oninput={(e) => setLevel(shown, fromSlider(Number((e.target as HTMLInputElement).value)))} />
    <input type="number" class="mono" aria-label="DPI" min={caps.min} max={caps.max} step={caps.step || 1} value={settings.dpi_levels[shown]}
      onchange={(e) => setLevel(shown, Number((e.target as HTMLInputElement).value))} />
  </div>
  <div class="roles small">
    <label><input type="radio" name="default-dpi" checked={settings.default_dpi_index === shown} onchange={() => (settings.default_dpi_index = shown)} />
      {t("mouse.perf.default")} <span class="mark">●</span></label>
    {#if info.onboard.has_dpi_shift}
      <label><input type="radio" name="shift-dpi" checked={settings.shift_dpi_index === shown} onchange={() => (settings.shift_dpi_index = shown)} />
        {t("mouse.perf.sniper")} <span class="mark">◎</span></label>
    {/if}
    <button class="ghost" disabled={format10 || settings.dpi_levels.length <= 1} onclick={() => removeLevel(shown)} aria-label={t("mouse.perf.remove")} title={t("mouse.perf.remove")}>✕</button>
  </div>
  {#if format10}
    <p class="muted small" data-testid="levels-fixed">{t("mouse.perf.levelsFixed")}</p>
  {/if}
</section>
<section>
  <h2><Term term="polling">{t("mouse.perf.pollingRate")}</Term></h2>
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

<style>
  .mono { font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace; font-variant-numeric: tabular-nums; }
  .levels { display: flex; gap: 4px; }
  .level { flex: 1; min-width: 0; padding: 7px 0 3px; font-size: 13px; line-height: 1.2; }
  .level span { display: block; height: 14px; font-size: 10px; color: var(--accent-2); }
  .level.on { background: var(--accent); border-color: var(--accent); color: var(--on-accent); font-weight: 700; }
  .level.on span { color: inherit; }
  .tune { display: flex; align-items: center; gap: 12px; }
  .tune input[type="range"] { flex: 1; min-width: 0; }
  .tune input[type="number"] { width: 84px; text-align: right; }
  .roles { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; }
  .roles label { display: flex; align-items: center; gap: 6px; }
  .roles .ghost { margin-left: auto; padding: 3px 8px; }
  .mark { color: var(--accent-2); font-size: 10px; }
  .segmented { align-self: stretch; }
  .segmented button { flex: 1; padding-inline: 4px; }
</style>
