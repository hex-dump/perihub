<script lang="ts">
  import { onDestroy } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { api, debounce, type MouseInfo, type ProfileSettings } from "../lib/api";
  import { isFormat10, MAX_LEVELS, removeLevel, snapDpi } from "../lib/dpi";
  import PollingRate from "../components/PollingRate.svelte";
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
  const format10 = $derived(isFormat10(info));

  const preview = debounce((dpi: number) => {
    // Marked before sending, so that reverting also covers a preview on its way.
    onpreview();
    api.previewDpi(dpi).catch(() => {});
  }, 150);

  function setLevel(i: number, value: number) {
    settings.dpi_levels[i] = snapDpi(caps, value);
    preview(settings.dpi_levels[i]);
  }

  function addLevel() {
    const last = settings.dpi_levels[settings.dpi_levels.length - 1] ?? 800;
    settings.dpi_levels.push(snapDpi(caps, last * 2));
  }

  // Logarithmic slider scale: more precision at low DPI, the values people actually use.
  const toSlider = (dpi: number) => Math.log(dpi / caps.min) / Math.log(caps.max / caps.min);
  const fromSlider = (x: number) => caps.min * Math.pow(caps.max / caps.min, x);
  let picked = $state<number | null>(null);
  const shown = $derived(Math.min(picked ?? activeLevel ?? settings.default_dpi_index, settings.dpi_levels.length - 1));
  onDestroy(() => preview.cancel());
</script>

<section>
  <div class="head">
    <h2><Term term="dpi">DPI</Term></h2>
    <span class="muted small">{caps.step ? t("mouse.perf.range", { min: caps.min, max: caps.max, step: caps.step }) : `${caps.min}–${caps.max} DPI`}</span>
  </div>
  <div class="levels">
    {#each settings.dpi_levels as dpi, i (i)}
      <button class="level mono" class:on={i === shown} aria-pressed={i === shown} onclick={() => (picked = i)}>
        {dpi}
        {#if activeLevel !== null}<span>{i === activeLevel ? t("mouse.perf.now") : ""}</span>{/if}
      </button>
    {/each}
    {#if !format10 && settings.dpi_levels.length < MAX_LEVELS}
      <button class="level add" onclick={addLevel} aria-label={t("mouse.perf.add")} title={t("mouse.perf.add")}>+</button>
    {/if}
  </div>
  <div class="tune">
    <input type="range" min="0" max="1" step="0.001" aria-label="DPI" value={toSlider(settings.dpi_levels[shown])}
      oninput={(e) => setLevel(shown, fromSlider(Number((e.target as HTMLInputElement).value)))} />
    <input type="number" class="mono" aria-label="DPI" min={caps.min} max={caps.max} step={caps.step || 1} value={settings.dpi_levels[shown]}
      onchange={(e) => setLevel(shown, Number((e.target as HTMLInputElement).value))} />
    <button class="ghost remove" disabled={format10 || settings.dpi_levels.length <= 1} onclick={() => removeLevel(settings, shown)} aria-label={t("mouse.perf.remove")} title={t("mouse.perf.remove")}>✕</button>
  </div>
  <div class="roles">
    <label class="field"><span>{t("mouse.perf.default")}</span>
      <select value={String(settings.default_dpi_index)} onchange={(e) => (settings.default_dpi_index = Number((e.target as HTMLSelectElement).value))}>
        {#each settings.dpi_levels as dpi, i (i)}<option value={String(i)}>{dpi}</option>{/each}
      </select></label>
    {#if info.onboard.has_dpi_shift}
      <label class="field"><span><Term term="sniper">{t("mouse.perf.sniper")}</Term></span>
        <select value={String(settings.shift_dpi_index)} onchange={(e) => (settings.shift_dpi_index = Number((e.target as HTMLSelectElement).value))}>
          {#each settings.dpi_levels as dpi, i (i)}<option value={String(i)}>{dpi}</option>{/each}
        </select></label>
    {/if}
  </div>
  {#if format10}
    <p class="muted small" data-testid="levels-fixed">{t("mouse.perf.levelsFixed")}</p>
  {/if}
  <p class="muted small desc">{t("mouse.perf.desc")}</p>
</section>
<section>
  <PollingRate {info} bind:settings {savedRateMs} />
</section>

<style>
  .mono { font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace; font-variant-numeric: tabular-nums; }
  .levels { display: flex; gap: 4px; }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 2px 12px; }
  .level { flex: 1; min-width: 0; min-height: 42px; padding: 3px 0; font-size: 13px; line-height: 1.2; }
  .level span { display: block; height: 15px; font-family: system-ui, sans-serif; font-size: 11px; font-weight: 400; color: var(--muted); overflow: hidden; }
  .level.on { background: var(--selection); border-color: var(--accent); color: var(--accent-2); font-weight: 700; }
  .add { font-size: 16px; }
  .tune { display: flex; align-items: center; gap: 10px; }
  .tune input[type="range"] { flex: 1; min-width: 0; height: 24px; }
  .tune input[type="number"] { width: 78px; text-align: right; }
  .tune .remove { padding: 5px 8px; }
  .roles { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .roles .field { gap: 3px; min-width: 0; }
  .desc { margin: 0; }
  /* At the default height the explanation would push the polling rate out of sight: the words above have it as a tip. */
  @media (max-height: 880px) { .desc { display: none; } }
</style>
