<script lang="ts">
  // A keyboard drawn as it is: its size and shape, the legends of its layout, and each key's LED where PeriHub
  // knows its colour (a slot at the top of the keycap, where a switch's LED sits). Keys are buttons when the page
  // lets the user pick one (remapping, a colour per key); otherwise the drawing is one picture with a name.
  import type { Legends, Physical } from "../lib/api";
  import { capLabel, capLegend, type KeyCap } from "../lib/keys";
  import { capsBounds, neighbour, type Direction } from "../lib/keyboardGeometry";
  import { isOff } from "../lib/keyboardColors";

  interface Props {
    g815?: boolean;
    caps: KeyCap[];
    legends: Legends;
    physical: Physical;
    /** The drawing's accessible name: which keyboard, its size and layout, and what its colours show. */
    label: string;
    /** A key's LED colour ("#rrggbb", black for off), or null where PeriHub does not know it: no slot is drawn. */
    led?: (cap: KeyCap) => string | null;
    /** How bright the LEDs are drawn, 0 to 1. */
    intensity?: number;
    /** The usage of the selected key. */
    selected?: number | null;
    /** State classes of a key: "custom", "draft", "locked", "zone". */
    capClass?: (cap: KeyCap) => string;
    /** A second line on the keycap, such as what a remapped key types. */
    sub?: (cap: KeyCap) => string;
    /** Said after the key's name, to screen readers and in its tooltip (its zone, colour or state). */
    describe?: (cap: KeyCap) => string;
    /** The key can be picked. */
    selectable?: (cap: KeyCap) => boolean;
    disabled?: boolean;
    /** Given: the keys are buttons. */
    onselect?: (cap: KeyCap) => void;
  }

  let {
    g815 = false,
    caps,
    legends,
    physical,
    label,
    led = () => null,
    intensity = 1,
    selected = null,
    capClass = () => "",
    sub = () => "",
    describe = () => "",
    selectable = () => true,
    disabled = false,
    onselect,
  }: Props = $props();

  const interactive = $derived(!!onselect);
  const keys = $derived(capsBounds(caps));
  const left = $derived(g815 ? 1.25 : 0);
  const top = $derived(g815 ? 1 : 0);
  const bounds = $derived({ width: keys.width + left, height: keys.height + top });

  /** Key unit in pixels: the board fits the card between these; below the smallest it scrolls inside the card. */
  const MIN_UNIT = 20;
  const MAX_UNIT = 50;
  /** The case and plate around the keys, in units (see the padding in the style). */
  const FRAME = 0.94;
  let fit = $state(0);
  /** Follows the width the card gives the drawing (not in environments without ResizeObserver, such as tests). */
  function measure(node: HTMLElement) {
    fit = node.clientWidth;
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => (fit = node.clientWidth));
    observer.observe(node);
    return { destroy: () => observer.disconnect() };
  }
  const unit = $derived(fit > 0 ? Math.max(MIN_UNIT, Math.min(MAX_UNIT, Math.floor(((fit - 4) / (bounds.width + FRAME)) * 4) / 4)) : 40);

  /** Letters, digits and punctuation take the light keycaps of a two-tone set; modifiers and the rest the other. */
  const ALPHA = new Set([0x2c, 0x31, 0x32, 0x64, 0x87, 0x89, ...Array.from({ length: 0x27 - 0x04 + 1 }, (_, i) => 0x04 + i),
    ...Array.from({ length: 0x38 - 0x2d + 1 }, (_, i) => 0x2d + i), ...Array.from({ length: 0x63 - 0x59 + 1 }, (_, i) => 0x59 + i)]);

  /** The key that takes Tab: the selected one, else the first that can be picked. */
  const tabStop = $derived(
    caps.find((c) => c.usage === selected && selectable(c))?.usage ?? caps.find((c) => selectable(c))?.usage ?? null,
  );
  let board = $state<HTMLElement | null>(null);

  const ARROWS: Record<string, Direction> = { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down" };

  function move(event: KeyboardEvent, cap: KeyCap) {
    const direction = ARROWS[event.key];
    if (!direction) return;
    event.preventDefault();
    const next = neighbour(caps.filter((c) => c === cap || selectable(c)), cap, direction);
    if (next) board?.querySelector<HTMLElement>(`[data-usage="${next.usage}"]`)?.focus();
  }

  /** The key's name as the system calls it, then what the page adds and what the keycap's second line says. */
  function name(cap: KeyCap): string {
    return [capLabel(cap.usage, legends, physical), describe(cap), sub(cap)].filter(Boolean).join(", ");
  }
</script>

<div class="kb-fit" use:measure>
  <div
    class="case"
    role={interactive ? "group" : "img"}
    aria-label={label}
    style:--u="{unit}px"
    style:--lit={intensity}
  >
    <div class="plate" bind:this={board} style:width="{bounds.width * unit}px" style:height="{bounds.height * unit}px">
      {#if g815}
        <!-- Physical landmarks only. No HID usages, LED slots or actions. -->
        <div class="g815" aria-hidden="true">
          {#each ["G1", "G2", "G3", "G4", "G5"] as key, i}
            <span class="cap mod" style:--x={0} style:--y={bounds.height - 5 + i} style:--w={1} style:--h={1}>
              <span class="top"><span class="legend">{key}</span></span>
            </span>
          {/each}
          <div class="modes">
            {#each ["M1", "M2", "M3", "MR"] as mode}<span>{mode}</span>{/each}
            <span><svg viewBox="0 0 24 24"><path d="M7 6h10q3 0 4 6l1 5q0 4-5-1H7q-5 5-5 1l1-5q1-6 4-6ZM6 11h5m-2.5-2.5v5M15 12h1m1-2h1"/></svg></span>
            <span><svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="4"/><path d="M12 1v4m0 14v4M1 12h4m14 0h4M4 4l3 3m10 10 3 3M4 20l3-3M17 7l3-3"/></svg></span>
          </div>
          <div class="media">
            <span><svg viewBox="0 0 24 24"><path d="M5 5v14m14-14L8 12l11 7Z"/></svg></span>
            <span><svg viewBox="0 0 24 24"><path d="M4 5v14l9-7ZM16 5v14m4-14v14"/></svg></span>
            <span><svg viewBox="0 0 24 24"><path d="M19 5v14M5 5l11 7-11 7Z"/></svg></span>
            <span><svg viewBox="0 0 24 24"><path d="M2 9h4l6-5v16l-6-5H2Zm13 0 7 7m0-7-7 7"/></svg></span>
          </div>
          <div class="roller"></div>
        </div>
      {/if}
      {#each caps as cap (cap.usage)}
        {@const color = led(cap)}
        {@const legend = capLegend(cap.usage, legends, physical)}
        {@const second = sub(cap)}
        {@const can = interactive && !disabled && selectable(cap)}
        <svelte:element
          this={interactive ? "button" : "span"}
          type={interactive ? "button" : undefined}
          class="cap {capClass(cap)}"
          class:mod={!ALPHA.has(cap.usage)}
          class:char={[...legend].length === 1}
          class:tight={[...legend].length > 3 && cap.w <= 1}
          class:selected={selected === cap.usage}
          class:lit={!!color && !isOff(color)}
          data-usage={cap.usage}
          style:--x={cap.x + left}
          style:--y={cap.y + top}
          style:--w={cap.w}
          style:--h={cap.h}
          style:--lip={cap.lip ?? 0}
          style:--led={color ?? "transparent"}
          aria-hidden={interactive ? undefined : "true"}
          aria-label={interactive ? name(cap) : undefined}
          aria-pressed={interactive ? selected === cap.usage : undefined}
          aria-disabled={interactive && !can ? "true" : undefined}
          title={interactive ? name(cap) : undefined}
          tabindex={interactive ? (cap.usage === tabStop ? 0 : -1) : undefined}
          onclick={interactive ? () => can && onselect?.(cap) : undefined}
          onkeydown={interactive ? (e: KeyboardEvent) => move(e, cap) : undefined}
        >
          {#if cap.lip}<span class="lip" aria-hidden="true"><span class="lip-top"></span></span>{/if}
          <span class="top">
            {#if color}<span class="led" class:off={isOff(color)} aria-hidden="true"></span>{/if}
            {#if cap.usage !== 0x2c}<span class="legend">{legend}</span>{/if}
            {#if second}<span class="sub">{second}</span>{/if}
          </span>
        </svelte:element>
      {/each}
    </div>
  </div>
</div>

<style>
  /* The drawing is as wide as the card allows; below the smallest key size it scrolls inside the card. */
  .kb-fit {
    width: 100%;
    min-width: 0;
    display: flex;
    overflow-x: auto;
    padding: 2px 0 4px;
  }

  /* The case: the keyboard's body, a little lighter than the plate the keys sit in. */
  /* Centred with auto margins, so a board wider than the card still scrolls from its left edge. */
  .case {
    --gap: max(1.5px, calc(var(--u) * 0.07));
    /* The theme's corner, never rounder than a small key allows. */
    --r: max(1px, min(calc(var(--radius-sm) * 0.55), calc(var(--u) * 0.12)));
    flex: none;
    margin-inline: auto;
    padding: calc(var(--u) * 0.35);
    border-radius: min(var(--radius), calc(var(--u) * 0.3));
    background: var(--kb-case);
    border: 1px solid var(--kb-case-line);
    box-shadow: inset 0 1px 0 var(--kb-case-hi), var(--shadow-card);
  }

  .plate {
    position: relative;
    box-sizing: content-box;
    padding: calc(var(--u) * 0.12);
    border-radius: min(var(--radius-sm), calc(var(--u) * 0.2));
    background: var(--kb-plate);
    box-shadow: inset 0 1px 3px rgb(0 0 0 / 0.35);
  }

  .modes, .media, .roller {
    position: absolute;
    top: calc(var(--u) * 0.22);
    display: flex;
    gap: calc(var(--u) * 0.25);
  }
  .modes { left: calc(var(--u) * 1.37); }
  .media { right: calc(var(--u) * 0.25); top: calc(var(--u) * 1.2); }
  .modes span, .media span {
    display: grid;
    place-items: center;
    width: calc(var(--u) * 0.75);
    height: calc(var(--u) * 0.75);
    border-radius: 50%;
    background: var(--kb-cap-mod);
    color: var(--kb-legend);
    font-size: calc(var(--u) * 0.31);
    box-shadow: inset 0 1px var(--kb-cap-hi), 0 2px var(--kb-skirt);
  }
  .modes span:nth-child(5) { margin-left: var(--u); }
  .g815 svg { width: 65%; fill: none; stroke: currentColor; stroke-width: 2; }
  .roller {
    right: calc(var(--u) * 0.25);
    width: calc(var(--u) * 3.75);
    height: calc(var(--u) * 0.65);
    border-radius: calc(var(--u) * 0.12);
    background: linear-gradient(#0008, transparent 40%, #000a),
      repeating-linear-gradient(90deg, var(--kb-cap-mod) 0 2px, var(--kb-cap-hi) 2px 3px);
  }

  /* A keycap: the skirt, and the top surface inset on it, higher at the back as on a sculpted cap. */
  .cap {
    position: absolute;
    left: calc(var(--x) * var(--u) + var(--u) * 0.12);
    top: calc(var(--y) * var(--u) + var(--u) * 0.12);
    width: calc(var(--w) * var(--u) - var(--gap));
    height: calc(var(--h) * var(--u) - var(--gap));
    padding: 0;
    border: none;
    border-radius: var(--r);
    background: var(--kb-skirt);
    color: var(--kb-legend);
    font: inherit;
    box-shadow: 0 1px 0 rgb(0 0 0 / 0.3);
    cursor: default;
  }

  /* The light a lit key spills on the plate around it. */
  .cap.lit {
    box-shadow:
      0 1px 0 rgb(0 0 0 / 0.3),
      0 0 calc(var(--u) * 0.22) calc(var(--u) * 0.02) color-mix(in srgb, var(--led) calc(var(--lit) * 70%), transparent);
  }

  .top {
    position: absolute;
    inset: max(1px, calc(var(--u) * 0.04)) max(1.5px, calc(var(--u) * 0.08)) max(2px, calc(var(--u) * 0.13));
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    /* Room at the top for the LED slot, drawn or not, so legends sit at the same height on every key. */
    padding: calc(var(--u) * 0.12 + max(1.5px, calc(var(--u) * 0.06))) calc(var(--u) * 0.08) calc(var(--u) * 0.05);
    border-radius: var(--r);
    background: var(--kb-cap);
    box-shadow: inset 0 1px 0 var(--kb-cap-hi);
    overflow: hidden;
  }

  .mod .top,
  .mod .lip-top {
    background: var(--kb-cap-mod);
  }

  /* The top row of a two-row Enter reaches left over the key before it. */
  .lip {
    --reach: calc(var(--u) * 0.12 + var(--r));
    position: absolute;
    top: 0;
    right: calc(100% - var(--reach));
    width: calc(var(--lip) * var(--u) + var(--reach));
    height: calc(var(--u) - var(--gap));
    border-radius: var(--r) 0 0 var(--r);
    background: var(--kb-skirt);
  }

  .lip-top {
    position: absolute;
    inset: max(1px, calc(var(--u) * 0.04)) 0 max(2px, calc(var(--u) * 0.13)) max(1.5px, calc(var(--u) * 0.08));
    border-radius: var(--r) 0 0 var(--r);
    background: var(--kb-cap);
    box-shadow: inset 0 1px 0 var(--kb-cap-hi);
  }

  .legend {
    max-width: 100%;
    font-size: clamp(6px, calc(var(--u) * 0.24), 12px);
    font-weight: 600;
    line-height: 1.1;
    letter-spacing: -0.01em;
    color: color-mix(in srgb, var(--led) calc(var(--lit) * var(--kb-tint)), var(--kb-legend));
    overflow-wrap: normal;
    pointer-events: none;
  }

  .mod .legend {
    color: color-mix(in srgb, var(--led) calc(var(--lit) * var(--kb-tint)), var(--kb-legend-mod));
  }

  .char .legend {
    font-size: clamp(7.5px, calc(var(--u) * 0.31), 15px);
  }

  /* Home, PgUp, Ins on a one-unit key: smaller, on one line. */
  .tight .top {
    padding-inline: calc(var(--u) * 0.05);
  }

  .tight .led {
    left: calc(var(--u) * 0.05);
  }

  .tight .legend {
    font-size: clamp(5px, calc(var(--u) * 0.2), 11px);
    letter-spacing: -0.03em;
    white-space: nowrap;
  }

  .cap:not(.lit) .legend {
    color: var(--kb-legend);
  }

  .cap.mod:not(.lit) .legend {
    color: var(--kb-legend-mod);
  }

  /* The LED slot: lit in the key's colour, dark when the LED is off, not drawn when the colour is not known. */
  .led {
    position: absolute;
    top: calc(var(--u) * 0.07);
    left: calc(var(--u) * 0.08);
    width: max(4px, calc(var(--u) * 0.26));
    height: max(1.5px, calc(var(--u) * 0.06));
    border-radius: 1px;
    background: var(--led);
    box-shadow: 0 0 calc(var(--u) * 0.12) color-mix(in srgb, var(--led) calc(var(--lit) * 90%), transparent);
  }

  .led.off {
    background: var(--kb-led-off);
    box-shadow: none;
  }

  /* The keys of the selected zone: the slot runs the width of the key. */
  .cap.zone .led {
    right: calc(var(--u) * 0.08);
    width: auto;
  }

  .sub {
    max-width: 100%;
    margin-top: auto;
    font-size: clamp(5.5px, calc(var(--u) * 0.2), 10px);
    font-weight: 600;
    line-height: 1.1;
    color: var(--kb-sub);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  button.cap {
    cursor: pointer;
  }

  button.cap[aria-disabled="true"] {
    cursor: default;
  }

  button.cap:hover:not([aria-disabled="true"]) :is(.top, .lip-top) {
    background: var(--kb-cap-hover);
  }

  button.cap:active:not([aria-disabled="true"]) :is(.top, .lip-top),
  .cap.selected :is(.top, .lip-top) {
    transform: translateY(1px);
  }

  button.cap:focus-visible {
    outline: 2px solid var(--text);
    box-shadow: 0 0 0 2px var(--bg);
    outline-offset: 2px;
    z-index: 3;
  }

  /* Selected: an accent ring and the cap pressed in. */
  .cap.selected:not(:focus-visible) {
    z-index: 2;
    box-shadow: 0 0 0 2px var(--accent);
  }

  /* Remapped: a corner flag; not saved yet: a dashed edge. Never the colour alone. */
  .cap.custom .top::after {
    content: "";
    position: absolute;
    right: 0;
    bottom: 0;
    border-style: solid;
    border-width: 0 0 max(4px, calc(var(--u) * 0.2)) max(4px, calc(var(--u) * 0.2));
    border-color: transparent transparent var(--ok) transparent;
  }

  .cap.draft .top {
    outline: 1.5px dashed var(--warn);
    outline-offset: -1.5px;
  }

  .cap.locked .legend {
    opacity: 0.8;
  }

  @media (prefers-reduced-motion: no-preference) {
    .top,
    .lip-top {
      transition: background-color 0.1s ease, transform 0.06s ease;
    }
  }
</style>
