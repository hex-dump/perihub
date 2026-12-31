<script lang="ts">
  import { onDestroy } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { api, debounce, type MouseInfo, type ProfileSettings } from "../lib/api";
  import { isFormat10, MAX_LEVELS, removeLevel, snapDpi, stepDpi } from "../lib/dpi";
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

  function addLevel(dpi = (settings.dpi_levels[settings.dpi_levels.length - 1] ?? 800) * 2) {
    settings.dpi_levels.push(snapDpi(caps, dpi));
    picked = settings.dpi_levels.length - 1;
  }

  // The scale is even up to 4000, the values people actually use, over most of its length; the rest is squeezed after it.
  const knee = $derived(caps.max > 6000 ? 4000 : caps.max);
  const share = $derived(knee < caps.max ? 0.7 : 1);
  const toScale = (dpi: number) =>
    dpi <= knee ? ((dpi - caps.min) / (knee - caps.min || 1)) * share : share + ((dpi - knee) / (caps.max - knee)) * (1 - share);
  const fromScale = (x: number) =>
    x <= share ? caps.min + (x / share) * (knee - caps.min) : knee + ((x - share) / (1 - share)) * (caps.max - knee);
  const ticks = $derived([caps.min, ...[1000, 2000, 3000, 4000].filter((n) => n > caps.min + 300 && n <= knee),
    ...(knee < caps.max ? [Math.round((knee + caps.max) / 200) * 100] : []), ...(ticksEnd(caps.max) ? [caps.max] : [])]);
  /** After 4000 the scale is squeezed: a mark for each 1000 shows it. */
  const marks = $derived(knee < caps.max ? Array.from({ length: Math.ceil((caps.max - knee) / 1000) - 1 }, (_, i) => knee + (i + 1) * 1000) : []);
  function ticksEnd(max: number) { return ![1000, 2000, 3000, 4000].includes(max); }
  /** How high each number stands over the scale: the lowest place where it covers no other. */
  const rows = $derived.by(() => {
    const height: number[] = [];
    const near = 84 / width;
    const byDpi = settings.dpi_levels.map((dpi, i) => ({ x: toScale(dpi), i })).sort((a, b) => a.x - b.x || a.i - b.i);
    byDpi.forEach(({ x, i }, n) => {
      const taken = byDpi.slice(0, n).filter((o) => x - o.x < near).map((o) => height[o.i]);
      height[i] = [0, 1, 2, 3, 4].find((r) => !taken.includes(r)) ?? 0;
    });
    return height;
  });
  const fixed = $derived(format10 || settings.dpi_levels.length <= 1);
  const color = (i: number) => `var(--dpi-${(i % 5) + 1})`;
  /** The arrow keys move by the mouse's own step, whatever the place on the scale. */
  function onkey(e: KeyboardEvent, i: number) {
    const way = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key];
    if (!way) return;
    e.preventDefault();
    setLevel(i, stepDpi(caps, settings.dpi_levels[i], way));
  }
  let picked = $state<number | null>(null);
  const shown = $derived(Math.min(picked ?? activeLevel ?? settings.default_dpi_index, settings.dpi_levels.length - 1));
  let windowWidth = $state(1280);
  /** About the width of the scale, beside the sections and the panel. */
  const width = $derived(Math.min(1100, Math.max(560, windowWidth - 650)));
  const KNOB = 26;
  /** A click on the line adds a speed there. */
  function addAt(e: MouseEvent) {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    addLevel(fromScale(Math.min(1, Math.max(0, (e.clientX - box.left) / box.width))));
  }
  /** The level pulled off the line, which goes away when it is let go. */
  let leaving = $state<number | null>(null);
  let release = () => {};
  function grab(e: PointerEvent, i: number) {
    picked = i;
    const from = e.clientY;
    const move = (m: PointerEvent) => (leaving = !fixed && Math.abs(m.clientY - from) > 60 ? i : null);
    const up = () => {
      release();
      if (leaving !== null) removeLevel(settings, leaving);
      leaving = null;
    };
    release = () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }
  const roles = (i: number) => [i === activeLevel && t("mouse.perf.now"), i === settings.default_dpi_index && t("mouse.perf.default"), isSniper(i) && t("mouse.perf.sniper")].filter(Boolean).join(", ");
  const isSniper = (i: number) => info.onboard.has_dpi_shift && i === settings.shift_dpi_index;
  onDestroy(() => { preview.cancel(); release(); });
</script>

<svelte:window bind:innerWidth={windowWidth} />

<div class="workbench">
<div class="side">
<section>
  <h2><Term term="dpi">DPI</Term></h2>
  <div class="rows">
    {#each settings.dpi_levels as dpi, i (i)}
      <button class="line mono" class:on={i === shown} style:--c={color(i)} aria-pressed={i === shown} onclick={() => (picked = i)}>
        <span class="dot" class:sniper={isSniper(i)}></span><span class="speed">{dpi}</span><span class="used">{roles(i)}</span>
      </button>
    {/each}
    {#if !format10 && settings.dpi_levels.length < MAX_LEVELS}
      <button class="line add" onclick={() => addLevel()}>{t("mouse.perf.add")}</button>
    {/if}
  </div>
</section>
<section>
  <PollingRate {info} bind:settings {savedRateMs} />
</section>
</div>

<div class="stage">
  <div class="scale" style:--knob="{KNOB}px">
    <button class="track" tabindex="-1" aria-hidden="true" disabled={format10 || settings.dpi_levels.length >= MAX_LEVELS} onclick={addAt}></button>
    {#each marks as n (n)}<span class="mark" style:--x={toScale(n)}></span>{/each}
    {#each ticks as n (n)}<span class="tick mono" style:--x={toScale(n)}>{n}</span>{/each}
    {#each settings.dpi_levels as dpi, i (i)}
      <span class="stem" class:leaving={leaving === i} style:--c={color(i)} style:--x={toScale(dpi)} style:--row={rows[i]}></span>
      <input type="number" class="tag mono" class:on={i === shown} class:leaving={leaving === i} style:--c={color(i)} style:--x={toScale(dpi)} style:--row={rows[i]}
        aria-label="DPI {i + 1}" min={caps.min} max={caps.max} step={caps.step || 1} value={dpi} onfocus={() => (picked = i)}
        onchange={(e) => { setLevel(i, Number(e.currentTarget.value)); e.currentTarget.value = String(settings.dpi_levels[i]); }} />
      <input type="range" min="0" max="1" step="0.0005" aria-label="DPI {i + 1}" aria-valuetext={String(dpi)} value={toScale(dpi)}
        class:sniper={isSniper(i)} class:on={i === shown} class:leaving={leaving === i} style:--c={color(i)}
        onpointerdown={(e) => grab(e, i)} onfocus={() => (picked = i)} onkeydown={(e) => onkey(e, i)}
        oninput={(e) => setLevel(i, fromScale(Number(e.currentTarget.value)))} />
    {/each}
  </div>
  <p class="muted hint" data-testid={format10 ? "levels-fixed" : undefined}>{t(format10 ? "mouse.perf.levelsFixed" : "mouse.perf.scale")}</p>
  <div class="switches" style:--c={color(shown)}>
    <div class="segmented">
      <button class:active={shown === settings.default_dpi_index} aria-pressed={shown === settings.default_dpi_index} onclick={() => (settings.default_dpi_index = shown)}>{t("mouse.perf.default")}</button>
      {#if info.onboard.has_dpi_shift}
        <button class:active={isSniper(shown)} aria-pressed={isSniper(shown)} onclick={() => (settings.shift_dpi_index = shown)}><span class="dot sniper"></span>{t("mouse.perf.sniper")}</button>
      {/if}
    </div>
    <div class="segmented"><button disabled={fixed} onclick={() => removeLevel(settings, shown)}>{t("mouse.perf.remove")}</button></div>
  </div>
</div>
</div>

<style>
  .mono { font-variant-numeric: tabular-nums; }

  .dot { display: inline-block; flex: none; width: 12px; height: 12px; margin: 0 4px 0 2px; border-radius: 50%; background: var(--c); }
  .dot.sniper { border-radius: 2px; transform: rotate(45deg) scale(.9); }
  .switches .dot { width: 9px; height: 9px; margin-right: 8px; }
  .speed { font-size: 17px; font-weight: 600; color: var(--c); }
  .add { color: var(--muted); }

  .hint { max-width: 60ch; margin: 0 auto 12px; text-align: center; text-wrap: balance; }

  /* One range for each level over the same line; only their knobs take the pointer. Everything stands on --y, the line. */
  .scale { --y: 236px; position: relative; width: 100%; max-width: 1100px; height: 300px; margin: 0 auto; }
  .track { position: absolute; left: calc(var(--knob) / 2); right: calc(var(--knob) / 2); top: calc(var(--y) - 14px); height: 28px; padding: 0; background: transparent; border: 0; cursor: copy; }
  .track:disabled { cursor: default; opacity: 1; }
  .track:hover:not(:disabled) { background: transparent; }
  .track::before { content: ""; position: absolute; inset: 12px 0; border-radius: 2px; background: var(--line-strong); }
  .track:hover:not(:disabled)::before { background: var(--line-hover); }
  .mark, .tick, .tag, .stem { position: absolute; left: calc(var(--x) * (100% - var(--knob)) + var(--knob) / 2); transform: translateX(-50%); }
  .mark { top: calc(var(--y) - 5px); width: 2px; height: 10px; background: var(--line-hover); pointer-events: none; }
  .tick { top: calc(var(--y) + 26px); font-size: 13px; color: var(--muted); }
  .tick::before { content: ""; position: absolute; left: calc(50% - 1px); top: -34px; width: 2px; height: 16px; background: var(--faint); }

  /* As on the drawing of the buttons, a line goes from each name to its place. */
  .stem { top: calc(var(--y) - 50px - var(--row) * 42px); height: calc(50px + var(--row) * 42px); width: 1px; background: var(--c); opacity: .55; pointer-events: none; }
  .tag { box-sizing: border-box; top: calc(var(--y) - 84px - var(--row) * 42px); width: 80px; height: 36px; padding: 0; font-size: 20px; font-weight: 600; text-align: center; color: var(--c); background: var(--bg); border: 0 solid var(--c); border-radius: 0; appearance: textfield; }
  .tag::-webkit-inner-spin-button { appearance: none; }
  .tag:hover { background: var(--panel); border-radius: var(--radius-sm); }
  .tag.on { z-index: 1; font-size: 26px; font-weight: 700; border-bottom-width: 2px; }

  .scale input[type="range"] { position: absolute; left: 0; top: calc(var(--y) - var(--knob) / 2); width: 100%; height: var(--knob); margin: 0; padding: 0; appearance: none; background: none; border: 0; pointer-events: none; }
  .scale input::-webkit-slider-runnable-track { height: var(--knob); background: none; border: 0; }
  .scale input::-webkit-slider-thumb { appearance: none; width: var(--knob); height: var(--knob); margin: 0; background: var(--c); border: 4px solid var(--bg); border-radius: 50%; box-shadow: none; pointer-events: auto; cursor: grab; }
  .scale input.sniper::-webkit-slider-thumb { border-radius: 4px; transform: rotate(45deg) scale(.84); }
  .scale input[type="range"].on { z-index: 1; }
  .scale input.on::-webkit-slider-thumb { outline: 2px solid var(--c); }
  .scale input[type="range"]:focus-visible { outline: none; }
  .scale input:focus-visible::-webkit-slider-thumb { outline: 3px solid var(--text); }
  .scale .leaving { opacity: .25; }
</style>
