<script lang="ts">
  // Realistic hardware keyboard visual with diffused per-zone LED backlight and shine-through keycaps.
  // Supports uniform layout proportions (60%, 75%, TKL, 100%) and simultaneous live lighting + key selection.
  import { onMount } from "svelte";
  import type { KeyboardLighting } from "../lib/api";
  import { previewFrame, ZONES } from "../lib/effects";
  import { APEX_3_TKL, keyboardLayout } from "../lib/keyboardLayout.svelte";
  import { capLabel, LAYOUT_HEIGHT, LAYOUT_WIDTH, layoutCaps, type KeyCap } from "../lib/keys";
  import type { FormFactor } from "../lib/keyboardFormFactor";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    lighting: KeyboardLighting;
    brightness: number;
    formFactor?: FormFactor;
    /** Selected RGB zone (0..7) when zone coloring is active. */
    selectedZone?: number | null;
    /** Selected key usage for key remapping. */
    selectedKey?: number | null;
    /** Per-key state class ("custom", "draft", "locked", ""). */
    keyClass?: (cap: KeyCap) => string;
    /** Per-key secondary binding label. */
    keySub?: (cap: KeyCap) => string;
    /** Whether a key can be clicked for remapping. */
    keyRemappable?: (cap: KeyCap) => boolean;
    disabled?: boolean;
    onselectkey?: (usage: number, zone: number) => void;
  }

  let {
    lighting,
    brightness,
    formFactor = "tkl",
    selectedZone = null,
    selectedKey = null,
    keyClass = () => "",
    keySub = () => "",
    keyRemappable = () => true,
    disabled = false,
    onselectkey,
  }: Props = $props();

  const layout = $derived(keyboardLayout(APEX_3_TKL, null));

  // Filter / project caps uniformly by form factor so 60%, 75%, TKL and 100% share identical keycap geometry.
  const visibleCaps = $derived.by(() => {
    const all = layoutCaps(layout.physical);
    if (formFactor === "60") {
      return all.filter((c) => c.y >= 1.2 && c.x < 15.1);
    }
    if (formFactor === "75") {
      return all.filter((c) => c.x < 16.5);
    }
    return all;
  });

  const bounds = $derived.by(() => {
    if (!visibleCaps.length) return { minX: 0, minY: 0, width: LAYOUT_WIDTH, height: LAYOUT_HEIGHT };
    const minX = Math.min(...visibleCaps.map((c) => c.x));
    const minY = Math.min(...visibleCaps.map((c) => c.y));
    const maxX = Math.max(...visibleCaps.map((c) => c.x + c.w));
    const maxY = Math.max(...visibleCaps.map((c) => c.y + c.h));
    return { minX, minY, width: maxX - minX, height: maxY - minY };
  });

  let fitWidth = $state(0);
  const MAX_UNIT = 54;
  const MIN_UNIT = 28;
  const unit = $derived(
    fitWidth > 0 ? Math.max(MIN_UNIT, Math.min(MAX_UNIT, (fitWidth - 52) / bounds.width)) : 46,
  );

  let zoneColors = $state<string[]>(Array(ZONES).fill("#ff5200"));

  const ANIMATED = ["breathing", "color_cycle", "reactive", "wave", "hardware_rainbow"];
  const FRAME_MS = 1000 / 30;
  const start = performance.now();
  let frame = 0;
  let last = -Infinity;
  const reducedMotion = () =>
    typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  const animated = () => ANIMATED.includes(lighting.type) && !reducedMotion();
  const watched = () => !document.hidden && document.hasFocus();

  function draw(now: number) {
    if (now - last >= FRAME_MS || !animated()) {
      zoneColors = previewFrame(lighting, now - start);
      last = now;
    }
    frame = animated() && watched() ? requestAnimationFrame(draw) : 0;
  }

  function restart() {
    if (!frame) frame = requestAnimationFrame(draw);
  }

  $effect(() => {
    JSON.stringify(lighting);
    restart();
  });

  onMount(() => {
    document.addEventListener("visibilitychange", restart);
    window.addEventListener("focus", restart);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("visibilitychange", restart);
      window.removeEventListener("focus", restart);
    };
  });

  function zoneOf(cap: KeyCap): number {
    const center = (cap.x - bounds.minX) + cap.w / 2;
    return Math.max(0, Math.min(ZONES - 1, Math.floor((center / bounds.width) * ZONES)));
  }

  const intensity = $derived(lighting.type === "off" ? 0 : Math.max(0, Math.min(1, brightness / 16)));
  const plateGradient = $derived(
    zoneColors.length
      ? `linear-gradient(90deg, ${zoneColors.map((c, i) => `${c} ${((i + 0.5) / zoneColors.length) * 100}%`).join(", ")})`
      : "none",
  );
</script>

<div class="deck-wrap" bind:clientWidth={fitWidth}>
  <div class="chassis" style:--lit={intensity}>
    <!-- Diffused LED plate behind the keycaps (how real backlit keyboards glow between keys) -->
    <div class="led-plate" style:width="{bounds.width * unit + 12}px" style:height="{bounds.height * unit + 12}px">
      <div class="led-diffuser" style:background={plateGradient} style:opacity={intensity * 0.56} aria-hidden="true"></div>
      <div class="board" style:width="{bounds.width * unit}px" style:height="{bounds.height * unit}px">
        {#each visibleCaps as cap (cap.usage)}
          {@const z = zoneOf(cap)}
          {@const led = zoneColors[z] ?? "#ff5200"}
          {@const isFnKey = cap.usage === 0xf0}
          {@const canClick = !disabled && keyRemappable(cap)}
          {@const stateCls = isFnKey ? "fn-key" : keyClass(cap)}
          <button
            type="button"
            class="cap {stateCls}"
            class:selected={selectedKey === cap.usage}
            class:zone-active={selectedZone === z}
            disabled={!canClick && !onselectkey}
            style:left="{(cap.x - bounds.minX) * unit}px"
            style:top="{(cap.y - bounds.minY) * unit}px"
            style:width="{cap.w * unit - 3}px"
            style:height="{cap.h * unit - 3}px"
            style:--led={led}
            title={isFnKey
              ? t("devices.lit.steelSeriesKey", { zone: z + 1 })
              : t(cap.locked ? "devices.lit.keyLocked" : "devices.lit.key", { label: capLabel(cap.usage, layout.legends, layout.physical), zone: z + 1 })}
            onclick={() => onselectkey?.(cap.usage, z)}
          >
            <span class="cap-top">
              <span class="legend" class:glow={intensity > 0.04} class:compact={isFnKey}>
                {isFnKey ? "SS" : capLabel(cap.usage, layout.legends, layout.physical)}
              </span>
              {#if keySub(cap)}
                <span class="sub">{keySub(cap)}</span>
              {/if}
            </span>
          </button>
        {/each}
      </div>
    </div>
  </div>
</div>

<style>
  .deck-wrap {
    width: 100%;
    display: flex;
    justify-content: center;
    overflow-x: auto;
  }

  /* Subtle, tight perimeter bezel that frames only the keyboard itself (never stretched). */
  .chassis {
    width: fit-content;
    flex: none;
    padding: 10px 11px 12px;
    border-radius: calc(var(--radius) + 2px);
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-card);
  }

  /* Recessed switch plate where the diffused RGB backlight spills between keycaps */
  .led-plate {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 6px;
    border-radius: var(--radius-sm);
    background: #0c0e13;
    border: 1px solid rgba(255, 255, 255, 0.04);
    box-shadow: inset 0 2px 8px rgba(0, 0, 0, 0.85);
    overflow: hidden;
  }

  .led-diffuser {
    position: absolute;
    inset: 3px;
    filter: blur(6px);
    pointer-events: none;
    transition: opacity 0.14s ease;
  }

  .board {
    position: relative;
    flex: none;
    z-index: 1;
  }

  /* Sculpted PBT keycap: solid opaque dark body so the LED plate glows strictly in the gaps & shine-through legends */
  .cap {
    position: absolute;
    padding: 2px 2px 4px;
    background: linear-gradient(180deg, #222631 0%, #14171e 100%);
    border: 1px solid #323847;
    border-radius: 5px;
    box-shadow: 0 2px 4px rgba(0, 0, 0, 0.85);
    cursor: pointer;
    transition: transform 0.06s ease, border-color 0.1s ease;
  }

  /* Never let global button:disabled fade keycaps into transparency over the RGB plate. */
  .cap:disabled {
    opacity: 1;
    cursor: default;
  }

  .cap-top {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    width: 100%;
    height: 100%;
    border-radius: 3.5px;
    background: linear-gradient(180deg, #2c313e 0%, #20242e 100%);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.11),
      inset 0 -1px 0 rgba(0, 0, 0, 0.4);
    padding: 1px 2px;
    overflow: hidden;
  }

  .cap:hover:not(:disabled) .cap-top {
    background: linear-gradient(180deg, #363c4c 0%, #272c38 100%);
  }

  .cap:active:not(:disabled) {
    transform: translateY(1px);
  }

  .cap.selected {
    border-color: var(--accent);
    box-shadow: 0 0 0 1.5px var(--accent), 0 2px 6px rgba(0, 0, 0, 0.8);
    z-index: 2;
  }

  .cap.zone-active:not(.selected) {
    border-color: color-mix(in srgb, var(--led) 75%, #ffffff);
  }

  .cap.custom:not(.selected) {
    border-color: var(--ok);
    box-shadow: inset 0 0 0 1px rgb(var(--ok-rgb) / 0.45), 0 2px 4px rgba(0, 0, 0, 0.85);
  }

  .cap.draft:not(.selected) {
    border-color: var(--warn);
    box-shadow: inset 0 0 0 1px rgb(var(--warn-rgb) / 0.55), 0 2px 4px rgba(0, 0, 0, 0.85);
  }

  .cap.locked .legend {
    opacity: 0.45;
  }

  .cap.fn-key {
    border-color: color-mix(in srgb, var(--accent) 65%, #323847);
  }

  .cap.fn-key .legend {
    color: #ffffff;
    font-weight: 700;
  }

  .legend.compact {
    font-size: 10px;
    letter-spacing: 0.04em;
  }

  /* Shine-through legend: readable neutral when off, crisp illuminated legend when on */
  .legend {
    font-size: 11px;
    font-weight: 600;
    line-height: 1.05;
    color: #9ba3b5;
    pointer-events: none;
    transition: color 0.12s ease, text-shadow 0.12s ease;
  }

  .legend.glow {
    color: color-mix(in srgb, var(--led) calc(var(--lit, 0) * 55% + 18%), #ffffff);
    text-shadow: 0 0 5px color-mix(in srgb, var(--led) calc(var(--lit, 0) * 65%), transparent);
  }

  .sub {
    font-size: 8.5px;
    font-weight: 600;
    color: var(--accent-2);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
  }
</style>
